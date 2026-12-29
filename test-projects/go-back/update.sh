sed 's/"version": "[0-9.]*"/"version": "'"$(cat next)"'"/' package.json > package.new && mv package.new package.json
echo "Updated to BosBooks v$(cat next)."
